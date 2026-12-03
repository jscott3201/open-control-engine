//! The engine tables kept from before a registered divergence was resolved.
//!
//! When a fix resolves an entry of the known-divergence register, the entry keeps the engine
//! table it was registered with, under a name of its own and bound by digest. These tests hold
//! each kept table to the frames where it parted from OpenModelica, and this engine's table to
//! OpenModelica at those columns, so the record of what changed stays checkable.

use std::collections::BTreeMap;

use oce_conformance::CombiTimeTable;

use super::{EVERY_FRAME, NEGATIVE_START, REGISTER, pilots};
use crate::open_modelica_event_triggers::{columns, sha256};

/// A kept table's text: the pulse-event fixture `<stem><ext>`, read relative to this file.
macro_rules! kept {
    ($stem:literal, $ext:literal) => {
        include_str!(concat!(
            "../fixtures/open_modelica/pulse_events/",
            $stem,
            $ext
        ))
    };
}

/// An engine table's columns by name: `time,<name>,...` then one row per frame.
fn engine_columns(table: &str) -> BTreeMap<&str, Vec<f64>> {
    let mut lines = table.lines();
    let names: Vec<&str> = lines.next().expect("a header").split(',').collect();
    let mut out: BTreeMap<&str, Vec<f64>> = names.iter().map(|n| (*n, Vec::new())).collect();
    for line in lines {
        for (name, cell) in names.iter().zip(line.split(',')) {
            out.get_mut(name)
                .expect("a column")
                .push(cell.parse().expect("a number"));
        }
    }
    out
}

/// A kept pre-change engine table: its pilot's stem, its text, and each column that moved with
/// the frames where the kept column parts from OpenModelica.
type KeptTable = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static [usize])],
);

/// `DVG-000008` (a negated sample in `clr`), resolved by issue #810: the register keeps the
/// tables of the engine that did not store `clr`'s previous value, and they differ from this
/// engine's in exactly the `Latch` and `Toggle` columns whose `clr` is true between instants.
/// The frames listed are where the kept table parts from OpenModelica; this engine's `latD`,
/// `togD`, `latS` and `togS` are `Exact` in the comparison above.
#[test]
fn the_resolved_clear_divergence_keeps_the_tables_of_the_engine_that_stored_no_clr() {
    let entry = &REGISTER[REGISTER
        .find(r#""id": "DVG-000008""#)
        .expect("DVG-000008 is registered")..];
    let entry = &entry[..entry.find(r#""id": "DVG-000009""#).expect("the next entry")];
    assert!(
        entry.contains(r#""state": "resolved""#),
        "DVG-000008 is resolved"
    );
    let kept: [KeptTable; 3] = [
        (
            "latch_clear",
            kept!("latch_clear", ".unstored_clear.engine.csv"),
            &[("latD", &[1, 3, 5, 7, 9]), ("togD", &[1, 2, 5, 6, 9])],
        ),
        (
            "mixed_fallback",
            kept!("mixed_fallback", ".unstored_clear.engine.csv"),
            &[("togD", &[1, 7])],
        ),
        (
            "clear_rise",
            kept!("clear_rise", ".unstored_clear.engine.csv"),
            &[
                ("latS", &[2, 3, 4, 5, 6, 7, 8, 9]),
                ("togS", &[2, 3, 4, 5, 6, 7, 8, 9]),
                ("latT", &[1]),
                ("togT", &[1]),
            ],
        ),
    ];
    for (stem, before, moved) in kept {
        assert!(entry.contains(&sha256(before.as_bytes())), "{stem}");
        let pilot = pilots()
            .into_iter()
            .find(|p| p.stem == stem)
            .expect("a pilot");
        let reference = CombiTimeTable::parse(pilot.canonical).expect("canonical table");
        let (names, rows) = columns(&reference);
        let (before, now) = (engine_columns(before), engine_columns(pilot.engine));
        assert_eq!(
            before.keys().collect::<Vec<_>>(),
            now.keys().collect::<Vec<_>>()
        );
        for (column, was) in &before {
            match moved.iter().find(|(n, _)| n == column) {
                None => assert_eq!(was, &now[column], "{stem} {column} did not move"),
                Some((_, frames)) => {
                    assert_ne!(was, &now[column], "{stem} {column} moved");
                    let om = names.iter().position(|n| n == column).expect(column);
                    let differ: Vec<usize> = (0..rows.len())
                        .filter(|&k| was[k].to_bits() != rows[k][om].to_bits())
                        .collect();
                    assert_eq!(&differ, frames, "{stem} {column} before the change");
                }
            }
        }
    }
}

/// `DVG-000014` (`SampleTrigger` fired no instant before `t = 0`), resolved by issue #835: the
/// register keeps the tables of the engine that clamped its sample index at `-1`
/// (`<stem>.clamped_index.engine.csv`, byte for byte the engine tables the entry was registered
/// with). Every column of them parts from OpenModelica at the frames the registration recorded,
/// and every column of this engine's tables equals OpenModelica at every frame: the three
/// pilots are `Exact` in the comparison above, with no row left.
#[test]
fn the_resolved_negative_start_divergence_keeps_the_tables_of_the_engine_that_clamped_its_index() {
    let entry = &REGISTER[REGISTER
        .find(&format!(r#""id": "{NEGATIVE_START}""#))
        .expect("DVG-000014 is registered")..];
    let entry = &entry[..entry
        .get(1..)
        .and_then(|rest| rest.find(r#""id": "DVG-"#))
        .map_or(entry.len(), |next| next + 1)];
    assert!(
        entry.contains(r#""state": "resolved""#),
        "DVG-000014 is resolved"
    );
    const TO_FRAME_5: &[usize] = &[0, 1, 2, 3, 4, 5];
    const FROM_FRAME_1: &[usize] = &[1, 2, 3, 4, 5, 6, 7, 8, 9];
    const FROM_FRAME_2: &[usize] = &[2, 3, 4, 5, 6, 7, 8, 9];
    let kept: [KeptTable; 3] = [
        (
            "sample_trigger_negative_start",
            kept!("sample_trigger_negative_start", ".clamped_index.engine.csv"),
            &[
                ("c1", EVERY_FRAME),
                ("c15", EVERY_FRAME),
                ("c2", EVERY_FRAME),
                ("c3", EVERY_FRAME),
                ("t1", TO_FRAME_5),
                ("t15", TO_FRAME_5),
                ("t2", TO_FRAME_5),
                ("t3", TO_FRAME_5),
            ],
        ),
        (
            "sample_trigger_negative_start_shifted",
            kept!(
                "sample_trigger_negative_start_shifted",
                ".clamped_index.engine.csv"
            ),
            &[
                ("c1h", EVERY_FRAME),
                ("c1n", EVERY_FRAME),
                ("c2h", EVERY_FRAME),
                ("c2a", EVERY_FRAME),
                ("t1h", TO_FRAME_5),
                ("t1n", TO_FRAME_5),
                ("t2h", TO_FRAME_5),
                ("t2a", TO_FRAME_5),
            ],
        ),
        (
            "sample_trigger_negative_start_off_grid",
            kept!(
                "sample_trigger_negative_start_off_grid",
                ".clamped_index.engine.csv"
            ),
            &[
                ("c1", FROM_FRAME_1),
                ("c15", FROM_FRAME_2),
                ("c2", FROM_FRAME_1),
                ("c3", FROM_FRAME_2),
                ("c1h", FROM_FRAME_1),
                ("c1n", FROM_FRAME_1),
                ("c2h", FROM_FRAME_1),
                ("c2a", FROM_FRAME_1),
                ("t1", &[1, 2, 3, 4]),
                ("t15", &[2, 3, 4]),
                ("t2", &[1, 2, 3, 4]),
                ("t3", &[2, 3, 4]),
                ("t1h", &[1, 2, 3, 4]),
                ("t1n", &[1, 2, 3, 4]),
                ("t2h", &[1, 2, 3, 4]),
                ("t2a", &[1, 2, 3, 4]),
            ],
        ),
    ];
    let mut columns_checked = 0;
    for (stem, before, moved) in kept {
        assert!(entry.contains(&sha256(before.as_bytes())), "{stem}");
        let pilot = pilots()
            .into_iter()
            .find(|p| p.stem == stem)
            .expect("a pilot");
        assert!(pilot.expect.is_empty(), "{stem}: every column is exact");
        let reference = CombiTimeTable::parse(pilot.canonical).expect("canonical table");
        let (names, rows) = columns(&reference);
        let (before, now) = (engine_columns(before), engine_columns(pilot.engine));
        assert_eq!(
            before.keys().collect::<Vec<_>>(),
            now.keys().collect::<Vec<_>>()
        );
        // Every output of the pilot moved; only the time column did not.
        assert_eq!(moved.len() + 1, before.len(), "{stem}");
        assert_eq!(before["time"], now["time"], "{stem}");
        for (column, frames) in moved {
            let om = names.iter().position(|n| n == column).expect(column);
            let parts = |table: &BTreeMap<&str, Vec<f64>>| -> Vec<usize> {
                (0..rows.len())
                    .filter(|&k| table[*column][k].to_bits() != rows[k][om].to_bits())
                    .collect()
            };
            assert_eq!(&parts(&before), frames, "{stem} {column} before the fix");
            assert_eq!(parts(&now), Vec::<usize>::new(), "{stem} {column} now");
            columns_checked += 1;
        }
    }
    assert_eq!(columns_checked, 32);
}
