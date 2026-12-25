//! `Latch` and `Toggle` store `clr`'s previous settled-rule value `w` beside `u`'s (issue #810,
//! the resolution of `DVG-000008`): `when clr` fires on `clr`'s rise, so a `clr` that a negated
//! sample holds true between instants does not clear what was set at an instant.
//!
//! The two shapes of the issue run through the facade here, per PR, against the values
//! OpenModelica 1.25.1 gave on the pinned Buildings classes: `latD`, `togD` of `LatchClearPilot`
//! and `latS`, `togS` of `ClearRisePilot`, in the tables `oce-conformance` keeps as
//! `<stem>.omc-1.25.1.canonical.csv` and compares nightly. In that version a sample falls after its
//! instant without an event, which is the engine's rule. In 1.27.1 it falls inside the instant and
//! these columns differ until the engine iterates events (issue #1166).
//! The stored bit is then followed across capture and restore at every frame and through the
//! blob entry.

use crate::{latch_frames::*, settled_rule_graphs::Graph};
/// Both columns over ten frames from `start`, 1 s apart.
fn columns(graph: &Graph, start: f64) -> (Vec<bool>, Vec<bool>) {
    let (mut engine, outputs) = loaded(graph);
    (0..10)
        .map(|k| {
            let row = frame(&mut engine, &outputs, start + k as f64, A[k]);
            (row[0], row[1])
        })
        .unzip()
}

#[test]
fn a_latch_set_at_an_instant_stays_set_under_a_negated_sample_on_clr_as_in_openmodelica() {
    // `LatchClearPilot`: OpenModelica 1.25.1's `latD` is 1 at every frame and `togD` 1 1 0 0 1 1
    // 0 0 1 1. The engine that stored no `clr` gave 1 0 1 0 ... for both.
    let (latch, toggle) = columns(&negated_sample_clear(), 0.0);
    assert_eq!(latch, [true; 10]);
    assert_eq!(
        toggle,
        [
            true, true, false, false, true, true, false, false, true, true
        ]
    );
}

#[test]
fn a_clr_already_true_before_a_frame_does_not_clear_when_a_level_holds_it_true() {
    // `ClearRisePilot`, frames at 1.5 + k s (the instants 2.5, 4.5, ... s are frames 1, 3,
    // ...): OpenModelica 1.25.1's `latS` and `togS` are 1 at every frame. The engine that stored no
    // `clr` gave 1 1 0 0 0 0 0 0 0 0. The same frames from t = 0 show the instants at the same
    // frames (0.5 s at frame 1) and give the same columns.
    for start in [1.5, 0.0] {
        let (latch, toggle) = columns(&sample_beside_a_level(), start);
        assert_eq!(latch, [true; 10], "start {start}");
        assert_eq!(toggle, [true; 10], "start {start}");
    }
}

#[test]
fn the_stored_clr_is_carried_by_a_snapshot_taken_at_any_frame() {
    // Both histories must exercise all nine public captures and suffixes.
    assert_eq!(
        super::latch_continuation::the_stored_clr_is_carried_by_a_snapshot_taken_at_any_frame(
            |engine| engine.state_snapshot().is_ok()
        ),
        [9, 9]
    );
}

#[test]
fn the_blob_entry_keeps_the_same_event_words_and_outputs_at_every_frame() {
    super::latch_continuation::the_blob_entry_keeps_the_same_event_words_and_outputs_at_every_frame(
    );
}
