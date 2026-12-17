//! Live arena checks on the same histories as the grouped facade tests.

#[test]
fn the_blob_entry_derives_the_same_plan_and_runs_the_same_frames() {
    super::event_continuation::the_blob_entry_derives_the_same_plan_and_runs_the_same_frames();
}

#[test]
fn a_restore_to_before_the_first_frame_runs_the_same_initial_frame() {
    super::event_continuation::a_restore_to_before_the_first_frame_runs_the_same_initial_frame();
}
